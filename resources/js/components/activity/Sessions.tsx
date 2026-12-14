import { router } from '@inertiajs/react';
import { useState } from 'react';
import { formatDuration } from '../../lib/format';
import type { Backend } from '../../types';
import { Checkbox, inputClass } from '../ui/form';
import { Badge, EmptyRow, SearchBox, Table, Tbody, Td, Th, Thead } from '../ui/Table';
import { blockers, SignalButtons, Statement, type SignalRequest } from './shared';

type Show = 'all' | 'active' | 'waiting' | 'transaction' | 'idle';

/** The processes a signal can reach; the server's own housekeeping ones ignore it. */
const SIGNALLED = ['client backend', 'autovacuum worker', 'parallel worker', 'walsender'];

const STATES: Record<string, { label: string; tone: 'gray' | 'green' | 'amber' | 'red' }> = {
    active: { label: 'activa', tone: 'green' },
    idle: { label: 'inactiva', tone: 'gray' },
    'idle in transaction': { label: 'en transacción', tone: 'amber' },
    'idle in transaction (aborted)': { label: 'transacción fallida', tone: 'red' },
};

function matches(session: Backend, show: Show): boolean {
    switch (show) {
        case 'active':
            return session.state === 'active';
        case 'waiting':
            return session.blockedBy.length > 0;
        case 'transaction':
            return session.state?.startsWith('idle in transaction') ?? false;
        case 'idle':
            return session.state === 'idle';
        default:
            return true;
    }
}

/** How long it has been doing what its state says. */
function elapsed(session: Backend): { seconds: number | null; of: string } {
    if (session.state === 'active') {
        return { seconds: session.querySeconds, of: 'en curso' };
    }

    if (session.state?.startsWith('idle in transaction')) {
        return { seconds: session.transactionSeconds, of: 'de transacción' };
    }

    if (session.state === 'idle') {
        return { seconds: session.stateSeconds, of: 'sin actividad' };
    }

    return { seconds: session.connectedSeconds, of: 'conectada' };
}

export default function Sessions({
    sessions,
    background,
    onAsk,
}: {
    sessions: Backend[];
    background: boolean;
    onAsk: (request: SignalRequest) => void;
}) {
    const [filter, setFilter] = useState('');
    const [show, setShow] = useState<Show>('all');

    const needle = filter.trim().toLowerCase();
    const shown = sessions.filter(
        (session) =>
            matches(session, show) &&
            (needle === '' ||
                [
                    String(session.pid),
                    session.user,
                    session.database,
                    session.application,
                    session.client,
                    session.query,
                ].some((value) => value?.toLowerCase().includes(needle))),
    );
    const active = sessions.filter((session) => session.state === 'active').length;
    const waiting = sessions.filter((session) => session.blockedBy.length > 0).length;

    return (
        <>
            <div className="mb-3 flex flex-wrap items-center gap-3">
                <SearchBox value={filter} onChange={setFilter} label="Filtrar sesiones" />
                <select
                    aria-label="Estado"
                    className={`${inputClass} sm:w-56`}
                    value={show}
                    onChange={(event) => setShow(event.target.value as Show)}
                >
                    <option value="all">Cualquier estado</option>
                    <option value="active">Activas</option>
                    <option value="waiting">Esperando un bloqueo</option>
                    <option value="transaction">En transacción sin hacer nada</option>
                    <option value="idle">Inactivas</option>
                </select>
                <Checkbox
                    id="activity-background"
                    checked={background}
                    onChange={(checked) =>
                        router.get(
                            '/activity',
                            { view: 'sessions', ...(checked ? { background: true } : {}) },
                            { preserveState: true, preserveScroll: true },
                        )
                    }
                    label="Procesos del servidor"
                />
                <span className="text-sm text-gray-500 dark:text-gray-400">
                    {sessions.length} en total · {active} {active === 1 ? 'activa' : 'activas'}
                    {waiting > 0 && (
                        <strong className="text-red-700 dark:text-red-300"> · {waiting} esperando un bloqueo</strong>
                    )}
                </span>
            </div>

            <Table>
                <Thead>
                    <Th>Proceso</Th>
                    <Th>Usuario y base</Th>
                    <Th>Estado</Th>
                    <Th>Tiempo</Th>
                    <Th>Consulta</Th>
                    <Th>
                        <span className="sr-only">Acciones</span>
                    </Th>
                </Thead>
                <Tbody>
                    {shown.map((session) => {
                        const state = session.state ? STATES[session.state] : undefined;
                        const time = elapsed(session);
                        const reachable = session.backendType === null || SIGNALLED.includes(session.backendType);

                        return (
                            <tr key={session.pid} className="hover:bg-gray-50 dark:hover:bg-gray-700/40">
                                <Td className="tabular-nums">
                                    <span className="font-medium">{session.pid}</span>
                                    {session.own && (
                                        <span className="mt-1 block">
                                            <Badge tone="blue">esta página</Badge>
                                        </span>
                                    )}
                                    {session.backendType !== null && session.backendType !== 'client backend' && (
                                        <span className="block text-xs text-gray-500 dark:text-gray-400">
                                            {session.backendType}
                                            {session.leaderPid !== null && ` de ${session.leaderPid}`}
                                        </span>
                                    )}
                                </Td>
                                <Td>
                                    <div className="min-w-32 break-words">
                                        <span className="font-medium">{session.user ?? '—'}</span>
                                        <span className="block text-gray-600 dark:text-gray-300">
                                            {session.database ?? '—'}
                                        </span>
                                        <span className="block text-xs text-gray-500 dark:text-gray-400">
                                            {[session.application, session.client].filter(Boolean).join(' · ')}
                                        </span>
                                    </div>
                                </Td>
                                <Td>
                                    {state ? (
                                        <Badge tone={state.tone}>{state.label}</Badge>
                                    ) : (
                                        <span className="text-gray-400">{session.state ?? '—'}</span>
                                    )}
                                    {session.waitType !== null && session.state === 'active' && (
                                        <span className="block text-xs text-gray-500 dark:text-gray-400">
                                            espera {session.waitType}: {session.waitEvent}
                                        </span>
                                    )}
                                    {session.blockedBy.length > 0 && (
                                        <span className="block text-xs font-semibold text-red-700 dark:text-red-300">
                                            bloqueada por {blockers(session.blockedBy)}
                                        </span>
                                    )}
                                </Td>
                                <Td className="whitespace-nowrap tabular-nums">
                                    {formatDuration(time.seconds)}
                                    <span className="block text-xs text-gray-500 dark:text-gray-400">{time.of}</span>
                                </Td>
                                <Td>
                                    <Statement text={session.query} truncated={session.queryTruncated} />
                                </Td>
                                <Td>
                                    {!session.own && reachable && (
                                        <SignalButtons
                                            request={session}
                                            cancellable={session.state === 'active' || session.state === null}
                                            onAsk={onAsk}
                                        />
                                    )}
                                </Td>
                            </tr>
                        );
                    })}
                    {shown.length === 0 && <EmptyRow columns={6}>Ninguna sesión coincide.</EmptyRow>}
                </Tbody>
            </Table>
        </>
    );
}
