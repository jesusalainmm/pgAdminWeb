import { Link } from '@inertiajs/react';
import type { ReactNode } from 'react';
import { formatBytes, formatCount, formatDuration, formatEpoch } from '../../lib/format';
import type { DatabaseStats, IoStats, ServerStats } from '../../types';
import { Card } from '../ui/PageHeader';
import { EmptyRow, Table, Tbody, Td, Th, Thead } from '../ui/Table';

const hint = 'text-xs text-gray-500 dark:text-gray-400';
const link = 'text-blue-700 underline dark:text-blue-300';

/** The share of block reads answered from shared buffers. Too little traffic says nothing about it. */
function hitRatio({ blocksHit, blocksRead }: DatabaseStats): string {
    const total = blocksHit + blocksRead;

    return total === 0 ? '—' : `${((100 * blocksHit) / total).toLocaleString('es', { maximumFractionDigits: 1 })} %`;
}

export function Databases({ databases }: { databases: DatabaseStats[] }) {
    return (
        <>
            <p className={`mb-3 ${hint}`}>Contadores acumulados desde la fecha de la última columna.</p>
            <Table>
                <Thead>
                    <Th>Base de datos</Th>
                    <Th>Conexiones</Th>
                    <Th>Confirmadas / deshechas</Th>
                    <Th>Aciertos de caché</Th>
                    <Th>Filas leídas</Th>
                    <Th>Insertadas / cambiadas / borradas</Th>
                    <Th>Temporales</Th>
                    <Th>Interbloqueos</Th>
                    <Th>Desde</Th>
                </Thead>
                <Tbody>
                    {databases.map((database) => (
                        <tr key={database.name} className="tabular-nums hover:bg-gray-50 dark:hover:bg-gray-700/40">
                            <Td>
                                <div className="min-w-32 font-medium break-words">{database.name}</div>
                            </Td>
                            <Td>{formatCount(database.connections)}</Td>
                            <Td className="whitespace-nowrap">
                                {formatCount(database.commits)} / {formatCount(database.rollbacks)}
                            </Td>
                            <Td>{hitRatio(database)}</Td>
                            <Td>{formatCount(database.rowsReturned)}</Td>
                            <Td className="whitespace-nowrap">
                                {formatCount(database.rowsInserted)} / {formatCount(database.rowsUpdated)} /{' '}
                                {formatCount(database.rowsDeleted)}
                            </Td>
                            <Td className="whitespace-nowrap">
                                {formatCount(database.tempFiles)}
                                <span className={`block ${hint}`}>{formatBytes(database.tempBytes)}</span>
                            </Td>
                            <Td>{formatCount(database.deadlocks)}</Td>
                            <Td className={`whitespace-nowrap ${hint}`}>{formatEpoch(database.since)}</Td>
                        </tr>
                    ))}
                </Tbody>
            </Table>
        </>
    );
}

function Operations({ count, bytes, time }: { count: number | null; bytes?: number | null; time?: number | null }) {
    if (count === null) {
        return <span className="text-gray-400">—</span>;
    }

    return (
        <>
            {formatCount(count)}
            {bytes !== undefined && bytes !== null && <span className={`block ${hint}`}>{formatBytes(bytes)}</span>}
            {time !== undefined && time !== null && (
                <span className={`block ${hint}`}>{formatDuration(time / 1000)}</span>
            )}
        </>
    );
}

export function InputOutput({ available, timing, rows }: { available: boolean; timing: boolean; rows: IoStats[] }) {
    if (!available) {
        return <Card>Las estadísticas de E/S (pg_stat_io) existen desde PostgreSQL 16.</Card>;
    }

    return (
        <>
            <p className={`mb-3 ${hint}`}>
                Operaciones acumuladas por tipo de proceso. «Aciertos» son los bloques que ya estaban en memoria.
                {!timing && (
                    <>
                        {' '}
                        Para medir tiempos, activa <code>track_io_timing</code> en{' '}
                        <Link href="/settings" className={link}>
                            Configuración
                        </Link>
                        .
                    </>
                )}
            </p>
            <Table>
                <Thead>
                    <Th>Proceso</Th>
                    <Th>Objeto y contexto</Th>
                    <Th>Lecturas</Th>
                    <Th>Escrituras</Th>
                    <Th>Ampliaciones</Th>
                    <Th>Aciertos</Th>
                    <Th>Desalojos</Th>
                    <Th>fsync</Th>
                </Thead>
                <Tbody>
                    {rows.map((row) => (
                        <tr
                            key={`${row.backendType}-${row.object}-${row.context}`}
                            className="tabular-nums hover:bg-gray-50 dark:hover:bg-gray-700/40"
                        >
                            <Td className="font-medium whitespace-nowrap">{row.backendType}</Td>
                            <Td className="whitespace-nowrap">
                                {row.object}
                                <span className={`block ${hint}`}>{row.context}</span>
                            </Td>
                            <Td>
                                <Operations
                                    count={row.reads}
                                    bytes={row.readBytes}
                                    time={timing ? row.readTime : null}
                                />
                            </Td>
                            <Td>
                                <Operations
                                    count={row.writes}
                                    bytes={row.writeBytes}
                                    time={timing ? row.writeTime : null}
                                />
                            </Td>
                            <Td>
                                <Operations count={row.extends} bytes={row.extendBytes} />
                            </Td>
                            <Td>
                                <Operations count={row.hits} />
                            </Td>
                            <Td>
                                <Operations count={row.evictions} />
                            </Td>
                            <Td>
                                <Operations count={row.fsyncs} />
                            </Td>
                        </tr>
                    ))}
                    {rows.length === 0 && <EmptyRow columns={8}>Todavía no hay operaciones registradas.</EmptyRow>}
                </Tbody>
            </Table>
        </>
    );
}

function Figures({ title, children, since }: { title: string; children: ReactNode; since?: number | null }) {
    return (
        <Card>
            <h2 className="mb-3 font-semibold">{title}</h2>
            <dl className="space-y-1.5 text-sm">{children}</dl>
            {since !== undefined && <p className={`mt-3 ${hint}`}>Desde {formatEpoch(since)}</p>}
        </Card>
    );
}

function Figure({ label, children }: { label: string; children: ReactNode }) {
    return (
        <div className="flex flex-wrap justify-between gap-x-3">
            <dt className="text-gray-600 dark:text-gray-300">{label}</dt>
            <dd className="font-medium tabular-nums">{children}</dd>
        </div>
    );
}

export function Server({ stats }: { stats: ServerStats }) {
    const { checkpointer, backgroundWriter, wal } = stats;
    const used = stats.maxConnections > 0 ? (100 * stats.connections) / stats.maxConnections : 0;

    return (
        <div className="grid gap-4 md:grid-cols-2">
            <Figures title="Servidor">
                <Figure label="Arrancado">{formatEpoch(stats.started)}</Figure>
                <Figure label="En marcha">{formatDuration(stats.uptimeSeconds)}</Figure>
                <Figure label="Papel">{stats.standby ? 'réplica (standby)' : 'principal'}</Figure>
                <Figure label="Conexiones de clientes">
                    {formatCount(stats.connections)} de {formatCount(stats.maxConnections)}
                </Figure>
                <div
                    role="progressbar"
                    aria-label="Conexiones en uso"
                    aria-valuenow={Math.round(used)}
                    aria-valuemin={0}
                    aria-valuemax={100}
                    className="h-2 overflow-hidden rounded bg-gray-200 dark:bg-gray-700"
                >
                    <div
                        className={used >= 80 ? 'h-full bg-red-600' : 'h-full bg-blue-600'}
                        style={{ width: `${Math.min(100, used)}%` }}
                    />
                </div>
            </Figures>

            {checkpointer && (
                <Figures title="Checkpoints" since={checkpointer.since}>
                    <Figure label="Programados">{formatCount(checkpointer.timed)}</Figure>
                    <Figure label="Pedidos">{formatCount(checkpointer.requested)}</Figure>
                    {checkpointer.done !== null && <Figure label="Realizados">{formatCount(checkpointer.done)}</Figure>}
                    <Figure label="Buffers escritos">{formatCount(checkpointer.buffersWritten)}</Figure>
                    <Figure label="Tiempo escribiendo">{formatDuration(checkpointer.writeTime / 1000)}</Figure>
                    <Figure label="Tiempo sincronizando">{formatDuration(checkpointer.syncTime / 1000)}</Figure>
                    {checkpointer.requested > checkpointer.timed && (
                        <p className="rounded bg-amber-50 p-2 text-xs text-amber-900 dark:bg-amber-950 dark:text-amber-200">
                            Hay más checkpoints pedidos que programados. Si no los lanzas tú, suele indicar que{' '}
                            <code>max_wal_size</code> es pequeño.
                        </p>
                    )}
                </Figures>
            )}

            <Figures title="Escritor en segundo plano" since={backgroundWriter.since}>
                <Figure label="Buffers limpiados">{formatCount(backgroundWriter.buffersCleaned)}</Figure>
                <Figure label="Paradas por su límite">{formatCount(backgroundWriter.stoppedAtLimit)}</Figure>
                <Figure label="Buffers asignados">{formatCount(backgroundWriter.buffersAllocated)}</Figure>
            </Figures>

            <Figures title="WAL" since={wal.since}>
                <Figure label="Registros">{formatCount(wal.records)}</Figure>
                <Figure label="Imágenes de página completa">{formatCount(wal.fullPageImages)}</Figure>
                <Figure label="Generado">{formatBytes(wal.bytes)}</Figure>
                <Figure label="Veces que wal_buffers se llenó">{formatCount(wal.buffersFull)}</Figure>
            </Figures>
        </div>
    );
}
