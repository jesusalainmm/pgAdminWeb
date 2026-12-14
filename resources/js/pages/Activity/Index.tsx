import { faRotate } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Head, Link, router, usePoll } from '@inertiajs/react';
import clsx from 'clsx';
import { useState } from 'react';
import Locks from '../../components/activity/Locks';
import Replication from '../../components/activity/Replication';
import Sessions from '../../components/activity/Sessions';
import type { SignalRequest } from '../../components/activity/shared';
import { Databases, InputOutput, Server } from '../../components/activity/Statistics';
import ConfirmDialog from '../../components/ui/ConfirmDialog';
import { Button, inputClass } from '../../components/ui/form';
import { PageHeader } from '../../components/ui/PageHeader';
import { useVisit } from '../../lib/useVisit';
import type { ActivitySnapshot } from '../../types';

const VIEWS: { view: ActivitySnapshot['view']; label: string }[] = [
    { view: 'sessions', label: 'Sesiones' },
    { view: 'locks', label: 'Bloqueos' },
    { view: 'databases', label: 'Bases de datos' },
    { view: 'io', label: 'E/S' },
    { view: 'server', label: 'Servidor' },
    { view: 'replication', label: 'Replicación' },
];

const INTERVALS = [0, 2, 5, 10, 30];
const INTERVAL_KEY = 'activity.interval';

function savedInterval(): number {
    try {
        const saved = localStorage.getItem(INTERVAL_KEY);

        return saved !== null && INTERVALS.includes(Number(saved)) ? Number(saved) : 10;
    } catch {
        return 10;
    }
}

/** Reads the view again every so often. Its interval is fixed, so a new one mounts another. */
function Poller({ seconds }: { seconds: number }) {
    // `rest` counts from the answer, so a slow server is never asked twice at once.
    usePoll(seconds * 1000, { only: ['snapshot'] }, { mode: 'rest' });

    return null;
}

function Content({ snapshot, onAsk }: { snapshot: ActivitySnapshot; onAsk: (request: SignalRequest) => void }) {
    switch (snapshot.view) {
        case 'sessions':
            return <Sessions sessions={snapshot.sessions} background={snapshot.background} onAsk={onAsk} />;
        case 'locks':
            return <Locks locks={snapshot.locks} truncated={snapshot.truncated} onAsk={onAsk} />;
        case 'databases':
            return <Databases databases={snapshot.databases} />;
        case 'io':
            return <InputOutput available={snapshot.available} timing={snapshot.timing} rows={snapshot.rows} />;
        case 'server':
            return <Server stats={snapshot} />;
        case 'replication':
            return <Replication {...snapshot} />;
    }
}

export default function ActivityIndex({ snapshot }: { snapshot: ActivitySnapshot }) {
    const [interval, setSeconds] = useState(savedInterval);
    const [request, setRequest] = useState<SignalRequest | null>(null);
    const signal = useVisit();

    const choose = (seconds: number) => {
        setSeconds(seconds);

        try {
            localStorage.setItem(INTERVAL_KEY, String(seconds));
        } catch {
            // Private mode: the choice lasts until the page closes.
        }
    };

    const close = () => {
        setRequest(null);
        signal.clear();
    };

    const send = ({ signal: kind, pid }: SignalRequest) => {
        if (kind === 'cancel') {
            signal.send('post', `/activity/${pid}/cancellation`, {}, close);
        } else {
            signal.send('delete', `/activity/${pid}`, {}, close);
        }
    };

    const terminating = request?.signal === 'terminate';

    return (
        <>
            <Head title="Actividad" />
            <PageHeader title="Actividad" subtitle="Lo que el servidor está haciendo y lo que ha hecho.">
                <div className="flex items-center gap-2">
                    <label htmlFor="activity-interval" className="text-sm text-gray-600 dark:text-gray-300">
                        Actualizar
                    </label>
                    <div className="w-32">
                        <select
                            id="activity-interval"
                            className={inputClass}
                            value={interval}
                            onChange={(event) => choose(Number(event.target.value))}
                        >
                            {INTERVALS.map((seconds) => (
                                <option key={seconds} value={seconds}>
                                    {seconds === 0 ? 'a mano' : `cada ${seconds} s`}
                                </option>
                            ))}
                        </select>
                    </div>
                    <Button variant="secondary" onClick={() => router.reload({ only: ['snapshot'] })}>
                        <FontAwesomeIcon icon={faRotate} />
                        <span className="sr-only sm:not-sr-only">Ahora</span>
                    </Button>
                </div>
            </PageHeader>

            <nav aria-label="Vistas de actividad" className="mb-4 flex flex-wrap gap-1">
                {VIEWS.map(({ view, label }) => (
                    <Link
                        key={view}
                        href={`/activity?view=${view}`}
                        aria-current={snapshot.view === view ? 'page' : undefined}
                        className={clsx(
                            'rounded-full px-3 py-1.5 text-sm font-medium',
                            snapshot.view === view
                                ? 'bg-blue-700 text-white'
                                : 'text-gray-700 hover:bg-gray-200 dark:text-gray-200 dark:hover:bg-gray-700',
                        )}
                    >
                        {label}
                    </Link>
                ))}
            </nav>

            <Content snapshot={snapshot} onAsk={setRequest} />

            {/* Not while asking, so the row in question doesn't move under the dialog. */}
            {interval > 0 && request === null && <Poller key={interval} seconds={interval} />}

            <ConfirmDialog
                open={request !== null}
                title={terminating ? 'Terminar la sesión' : 'Cancelar la consulta'}
                confirmLabel={terminating ? 'Terminar la sesión' : 'Cancelar la consulta'}
                error={signal.errors.form}
                busy={signal.processing}
                onClose={close}
                onConfirm={() => request && send(request)}
            >
                <p>
                    Proceso <strong>{request?.pid}</strong>
                    {request?.user && (
                        <>
                            , de <strong className="break-all">{request.user}</strong>
                        </>
                    )}
                    {request?.database && (
                        <>
                            {' '}
                            en <strong className="break-all">{request.database}</strong>
                        </>
                    )}
                    .
                </p>
                <p>
                    {terminating
                        ? 'Se cerrará su conexión y se deshará la transacción que tenga abierta.'
                        : 'Se detendrá lo que esté ejecutando; la sesión seguirá abierta.'}
                </p>
            </ConfirmDialog>
        </>
    );
}
