import { formatBytes, formatDuration, formatEpoch } from '../../lib/format';
import type { ActivitySnapshot } from '../../types';
import { Card } from '../ui/PageHeader';
import { Badge, EmptyRow, Table, Tbody, Td, Th, Thead } from '../ui/Table';

type Snapshot = Extract<ActivitySnapshot, { view: 'replication' }>;

const hint = 'text-xs text-gray-500 dark:text-gray-400';
const heading = 'mb-2 font-semibold';

export default function Replication({ walLevel, standby, senders, slots }: Omit<Snapshot, 'view'>) {
    const holding = slots.filter((slot) => !slot.active);

    return (
        <div className="space-y-5">
            <p className="text-sm text-gray-600 dark:text-gray-300">
                <code>wal_level</code> es <strong>{walLevel}</strong>
                {walLevel !== 'logical' && '; la replicación lógica necesita «logical»'}.
            </p>

            {standby && (
                <Card>
                    <h2 className={heading}>Este servidor es una réplica</h2>
                    <p className="text-sm">
                        Recibido hasta <code>{standby.receivedLsn ?? '—'}</code>, aplicado hasta{' '}
                        <code>{standby.replayedLsn ?? '—'}</code>. La última transacción aplicada se confirmó hace{' '}
                        {formatDuration(standby.replayDelaySeconds)}.
                    </p>
                </Card>
            )}

            <section>
                <h2 className={heading}>Quién recibe WAL de este servidor</h2>
                <Table>
                    <Thead>
                        <Th>Proceso</Th>
                        <Th>Cliente</Th>
                        <Th>Estado</Th>
                        <Th>Aplicado hasta</Th>
                        <Th>Retraso</Th>
                        <Th>Escrito / en disco / aplicado</Th>
                    </Thead>
                    <Tbody>
                        {senders.map((sender) => (
                            <tr key={sender.pid} className="tabular-nums">
                                <Td>
                                    <span className="font-medium">{sender.pid}</span>
                                    <span className={`block ${hint}`}>{sender.user}</span>
                                </Td>
                                <Td>
                                    {sender.application ?? '—'}
                                    <span className={`block ${hint}`}>{sender.client}</span>
                                </Td>
                                <Td>
                                    {sender.state ?? '—'}
                                    {sender.syncState && <span className={`block ${hint}`}>{sender.syncState}</span>}
                                </Td>
                                <Td className="font-mono text-xs">{sender.replayedLsn ?? '—'}</Td>
                                <Td>{formatBytes(sender.lagBytes)}</Td>
                                <Td className="whitespace-nowrap">
                                    {[sender.writeLagSeconds, sender.flushLagSeconds, sender.replayLagSeconds]
                                        .map(formatDuration)
                                        .join(' / ')}
                                </Td>
                            </tr>
                        ))}
                        {senders.length === 0 && <EmptyRow columns={6}>Nadie está recibiendo WAL.</EmptyRow>}
                    </Tbody>
                </Table>
            </section>

            <section>
                <h2 className={heading}>Slots de replicación</h2>
                {holding.length > 0 && (
                    <p className="mb-2 rounded bg-amber-50 p-3 text-sm text-amber-900 dark:bg-amber-950 dark:text-amber-200">
                        Un slot inactivo retiene WAL hasta que alguien lo lea o se elimine, y puede llenar el disco.
                        Comprueba que su consumidor siga existiendo antes de eliminarlo con{' '}
                        <code>pg_drop_replication_slot</code> desde el editor SQL.
                    </p>
                )}
                <Table>
                    <Thead>
                        <Th>Slot</Th>
                        <Th>Tipo</Th>
                        <Th>Situación</Th>
                        <Th>WAL retenido</Th>
                        <Th>Posición</Th>
                    </Thead>
                    <Tbody>
                        {slots.map((slot) => (
                            <tr key={slot.name}>
                                <Td>
                                    <div className="min-w-32 font-medium break-words">{slot.name}</div>
                                    {slot.temporary && <span className={hint}>temporal</span>}
                                </Td>
                                <Td>
                                    {slot.kind === 'logical' ? 'lógico' : 'físico'}
                                    <span className={`block ${hint}`}>
                                        {[slot.database, slot.plugin].filter(Boolean).join(' · ')}
                                    </span>
                                </Td>
                                <Td>
                                    {slot.active ? (
                                        <Badge tone="green">activo ({slot.activePid})</Badge>
                                    ) : (
                                        <Badge tone="amber">inactivo</Badge>
                                    )}
                                    {slot.inactiveSince !== null && (
                                        <span className={`block ${hint}`}>desde {formatEpoch(slot.inactiveSince)}</span>
                                    )}
                                    {slot.invalidationReason && (
                                        <span className="block text-xs text-red-700 dark:text-red-300">
                                            invalidado: {slot.invalidationReason}
                                        </span>
                                    )}
                                </Td>
                                <Td className="tabular-nums">
                                    {formatBytes(slot.retainedBytes)}
                                    {slot.walStatus && <span className={`block ${hint}`}>{slot.walStatus}</span>}
                                </Td>
                                <Td className="font-mono text-xs">{slot.confirmedLsn ?? slot.restartLsn ?? '—'}</Td>
                            </tr>
                        ))}
                        {slots.length === 0 && <EmptyRow columns={5}>No hay slots.</EmptyRow>}
                    </Tbody>
                </Table>
            </section>
        </div>
    );
}
