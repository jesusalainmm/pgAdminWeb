import { useState } from 'react';
import { formatDuration } from '../../lib/format';
import type { LockEntry } from '../../types';
import { Checkbox } from '../ui/form';
import { Badge, EmptyRow, Table, Tbody, Td, Th, Thead } from '../ui/Table';
import { blockers, SignalButtons, Statement, type SignalRequest } from './shared';

export default function Locks({
    locks,
    truncated,
    onAsk,
}: {
    locks: LockEntry[];
    truncated: boolean;
    onAsk: (request: SignalRequest) => void;
}) {
    const [conflicts, setConflicts] = useState(false);

    const blocking = new Set(locks.flatMap((lock) => lock.blockedBy));
    const inConflict = (lock: LockEntry) => !lock.granted || (lock.pid !== null && blocking.has(lock.pid));
    const shown = conflicts ? locks.filter(inConflict) : locks;
    const waiting = locks.filter((lock) => !lock.granted).length;

    return (
        <>
            <div className="mb-3 flex flex-wrap items-center gap-3">
                <Checkbox
                    id="locks-conflicts"
                    checked={conflicts}
                    onChange={setConflicts}
                    label="Solo los que esperan o hacen esperar"
                />
                <span className="text-sm text-gray-500 dark:text-gray-400">
                    {locks.length} {locks.length === 1 ? 'bloqueo' : 'bloqueos'}
                    {waiting > 0 && (
                        <strong className="text-red-700 dark:text-red-300"> · {waiting} sin conceder</strong>
                    )}
                    {truncated && ' · hay más, se muestran los primeros'}
                </span>
            </div>

            <Table>
                <Thead>
                    <Th>Proceso</Th>
                    <Th>Objeto</Th>
                    <Th>Modo</Th>
                    <Th>Situación</Th>
                    <Th>Consulta</Th>
                    <Th>
                        <span className="sr-only">Acciones</span>
                    </Th>
                </Thead>
                <Tbody>
                    {shown.map((lock, index) => (
                        <tr
                            // A lock has no identity of its own, and the list is read again as a whole.
                            key={`${lock.pid}-${lock.kind}-${lock.mode}-${lock.relation ?? lock.target}-${index}`}
                            className="hover:bg-gray-50 dark:hover:bg-gray-700/40"
                        >
                            <Td>
                                <span className="font-medium tabular-nums">{lock.pid ?? 'preparada'}</span>
                                <span className="block text-xs break-words text-gray-500 dark:text-gray-400">
                                    {[lock.user, lock.database].filter(Boolean).join(' · ')}
                                </span>
                            </Td>
                            <Td>
                                <div className="max-w-64 min-w-32 break-words">
                                    {lock.relation ?? lock.target ?? '—'}
                                    <span className="block text-xs text-gray-500 dark:text-gray-400">{lock.kind}</span>
                                </div>
                            </Td>
                            <Td className="text-xs">{lock.mode}</Td>
                            <Td>
                                {lock.granted ? (
                                    <Badge tone="gray">concedido</Badge>
                                ) : (
                                    <>
                                        <Badge tone="red">esperando</Badge>
                                        <span className="block text-xs tabular-nums">
                                            {formatDuration(lock.waitingSeconds)}
                                        </span>
                                        {lock.blockedBy.length > 0 && (
                                            <span className="block text-xs font-semibold text-red-700 dark:text-red-300">
                                                por {blockers(lock.blockedBy)}
                                            </span>
                                        )}
                                    </>
                                )}
                                {lock.granted && lock.pid !== null && blocking.has(lock.pid) && (
                                    <span className="mt-1 block">
                                        <Badge tone="amber">hace esperar</Badge>
                                    </span>
                                )}
                            </Td>
                            <Td>
                                <Statement text={lock.query} />
                            </Td>
                            <Td>
                                {lock.pid !== null && (
                                    <SignalButtons
                                        request={{ pid: lock.pid, user: lock.user, database: lock.database }}
                                        cancellable={lock.state === 'active' || lock.state === null}
                                        onAsk={onAsk}
                                    />
                                )}
                            </Td>
                        </tr>
                    ))}
                    {shown.length === 0 && (
                        <EmptyRow columns={6}>
                            {conflicts ? 'Nadie está esperando un bloqueo.' : 'No hay bloqueos de otras sesiones.'}
                        </EmptyRow>
                    )}
                </Tbody>
            </Table>
        </>
    );
}
