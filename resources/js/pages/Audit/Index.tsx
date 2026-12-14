import { Head, Link, router } from '@inertiajs/react';
import { useState, type SubmitEvent } from 'react';
import { Button, Checkbox, inputClass } from '../../components/ui/form';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { Badge, EmptyRow, Table, Tbody, Td, Th, Thead } from '../../components/ui/Table';
import { formatMoment } from '../../lib/format';
import type { AuditEntry } from '../../types';

interface Props {
    enabled: boolean;
    days: number;
    server: string;
    entries: AuditEntry[];
    user: string | null;
    failed: boolean;
    page: number;
    older: boolean;
}

/** Object names come percent-encoded in the path they were recorded from. */
function readable(target: string): string {
    try {
        return decodeURIComponent(target);
    } catch {
        return target;
    }
}

function address(user: string, failed: boolean, page = 1): string {
    const query = new URLSearchParams();

    if (user.trim() !== '') {
        query.set('user', user.trim());
    }

    if (failed) {
        query.set('failed', '1');
    }

    if (page > 1) {
        query.set('page', String(page));
    }

    return query.size > 0 ? `/audit?${query}` : '/audit';
}

export default function AuditIndex({ enabled, days, server, entries, user, failed, page, older }: Props) {
    const [name, setName] = useState(user ?? '');

    const search = (event: SubmitEvent) => {
        event.preventDefault();
        router.get(address(name, failed), {}, { preserveState: true });
    };

    const pageLink = 'text-blue-700 hover:underline dark:text-blue-300';

    return (
        <>
            <Head title="Auditoría" />
            <PageHeader
                title="Auditoría"
                subtitle={`Accesos y cambios hechos desde esta aplicación por quienes iniciaron sesión en ${server}.`}
            />

            {!enabled ? (
                <Card>
                    La auditoría está desactivada. Se activa con <code>PGWEB_AUDIT=true</code> en la configuración del
                    servidor de la aplicación.
                </Card>
            ) : (
                <>
                    <form onSubmit={search} className="mb-3 flex flex-wrap items-center gap-3">
                        <div className="w-56">
                            <input
                                type="search"
                                aria-label="Usuario"
                                placeholder="Usuario exacto…"
                                maxLength={63}
                                className={inputClass}
                                value={name}
                                onChange={(event) => setName(event.target.value)}
                            />
                        </div>
                        <Button type="submit" variant="secondary">
                            Filtrar
                        </Button>
                        <Checkbox
                            id="audit-failed"
                            checked={failed}
                            onChange={(value) => router.get(address(name, value), {}, { preserveState: true })}
                            label="Solo lo que falló"
                        />
                        <span className="text-xs text-gray-500 dark:text-gray-400">
                            Las entradas se borran a los {days} días.
                        </span>
                    </form>

                    <Table>
                        <Thead>
                            <Th>Cuándo</Th>
                            <Th>Usuario</Th>
                            <Th>Qué</Th>
                            <Th>Dónde</Th>
                            <Th>Resultado</Th>
                        </Thead>
                        <Tbody>
                            {entries.map((entry) => (
                                <tr key={entry.id} className="hover:bg-gray-50 dark:hover:bg-gray-700/40">
                                    <Td className="whitespace-nowrap tabular-nums">{formatMoment(entry.created_at)}</Td>
                                    <Td>
                                        <span className="font-medium">{entry.username}</span>
                                        <span className="block text-xs text-gray-500 dark:text-gray-400">
                                            {entry.ip}
                                        </span>
                                    </Td>
                                    <Td>
                                        <div className="min-w-48 break-words">
                                            {entry.action}
                                            {entry.detail !== '' && (
                                                <span className="block text-xs text-gray-500 dark:text-gray-400">
                                                    {entry.detail}
                                                </span>
                                            )}
                                        </div>
                                    </Td>
                                    <Td>
                                        <div className="max-w-96 min-w-56 text-xs break-words">
                                            {entry.connection}
                                            {entry.target !== '' && (
                                                <code className="block text-gray-500 dark:text-gray-400">
                                                    {readable(entry.target)}
                                                </code>
                                            )}
                                        </div>
                                    </Td>
                                    <Td>
                                        {entry.succeeded ? (
                                            <Badge tone="green">correcto</Badge>
                                        ) : (
                                            <Badge tone="red">falló</Badge>
                                        )}
                                    </Td>
                                </tr>
                            ))}
                            {entries.length === 0 && <EmptyRow columns={5}>No hay entradas que mostrar.</EmptyRow>}
                        </Tbody>
                    </Table>

                    {(page > 1 || older) && (
                        <nav aria-label="Páginas" className="mt-3 flex items-center gap-4 text-sm">
                            {page > 1 && (
                                <Link href={address(user ?? '', failed, page - 1)} className={pageLink}>
                                    ← Más recientes
                                </Link>
                            )}
                            <span className="text-gray-500 dark:text-gray-400">Página {page}</span>
                            {older && (
                                <Link href={address(user ?? '', failed, page + 1)} className={pageLink}>
                                    Más antiguas →
                                </Link>
                            )}
                        </nav>
                    )}
                </>
            )}
        </>
    );
}
