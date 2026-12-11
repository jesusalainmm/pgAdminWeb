import { Head } from '@inertiajs/react';
import { PageHeader } from '../../components/ui/PageHeader';
import { EmptyRow, Table, Tbody, Td, Th, Thead } from '../../components/ui/Table';
import { formatBytes } from '../../lib/format';
import type { TablespaceEntry } from '../../types';

export default function TablespacesIndex({ tablespaces }: { tablespaces: TablespaceEntry[] }) {
    return (
        <>
            <Head title="Tablespaces" />
            <PageHeader
                title="Tablespaces"
                subtitle="Carpetas del servidor donde PostgreSQL puede guardar bases de datos y objetos."
            />

            <Table>
                <Thead>
                    <Th>Nombre</Th>
                    <Th>Propietario</Th>
                    <Th>Ubicación</Th>
                    <Th className="text-right">Tamaño</Th>
                    <Th className="hidden md:table-cell">Opciones</Th>
                </Thead>
                <Tbody>
                    {tablespaces.map((tablespace) => (
                        <tr key={tablespace.name} className="hover:bg-gray-50 dark:hover:bg-gray-700/40">
                            <Td>
                                <span className="font-medium">{tablespace.name}</span>
                                {tablespace.comment && (
                                    <span className="block text-xs text-gray-500 dark:text-gray-400">
                                        {tablespace.comment}
                                    </span>
                                )}
                            </Td>
                            <Td>{tablespace.owner}</Td>
                            <Td className="font-mono text-xs break-all">
                                {tablespace.location || '(por defecto del servidor)'}
                            </Td>
                            <Td className="text-right tabular-nums">{formatBytes(tablespace.size)}</Td>
                            <Td className="hidden font-mono text-xs md:table-cell">
                                {tablespace.options.join(', ') || '—'}
                            </Td>
                        </tr>
                    ))}
                    {tablespaces.length === 0 && <EmptyRow columns={5}>No hay tablespaces.</EmptyRow>}
                </Tbody>
            </Table>
        </>
    );
}
