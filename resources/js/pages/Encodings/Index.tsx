import { router } from '@inertiajs/react';
import { Head } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import { Button } from '../../components/ui/form';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { Badge, EmptyRow, SearchBox, Table, Tbody, Td, Th, Thead } from '../../components/ui/Table';
import type { CollationEntry, EncodingEntry } from '../../types';

interface Props {
    encodings: EncodingEntry[];
    collations: { items: CollationEntry[]; total: number };
    filter: string;
    page: number;
    per_page: number;
}

export default function EncodingsIndex({ encodings, collations, filter, page, per_page: perPage }: Props) {
    const [text, setText] = useState(filter);
    const first = useRef(true);
    const pages = Math.max(1, Math.ceil(collations.total / perPage));

    const go = (to: number, search = text) =>
        router.get(
            '/encodings',
            { filter: search || undefined, page: to > 1 ? to : undefined },
            { preserveState: true, replace: true },
        );

    // Waits for a pause in typing before asking the server.
    useEffect(() => {
        if (first.current) {
            first.current = false;

            return;
        }

        const timer = setTimeout(() => go(1, text), 300);

        return () => clearTimeout(timer);
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [text]);

    return (
        <>
            <Head title="Codificaciones" />
            <PageHeader
                title="Codificaciones y collations"
                subtitle="Lo que el servidor sabe guardar y comparar. Una base de datos se crea con una de ellas."
            />

            <div className="grid grid-cols-1 gap-6 xl:grid-cols-3">
                <section>
                    <h2 className="mb-2 font-semibold">Codificaciones</h2>
                    <Table>
                        <Thead>
                            <Th>Nombre</Th>
                            <Th>Uso</Th>
                            <Th className="text-right">Bases</Th>
                        </Thead>
                        <Tbody>
                            {encodings.map((encoding) => (
                                <tr key={encoding.name}>
                                    <Td className="font-mono text-xs">{encoding.name}</Td>
                                    <Td>
                                        {encoding.server ? (
                                            <Badge tone="green">servidor</Badge>
                                        ) : (
                                            <Badge>solo cliente</Badge>
                                        )}
                                    </Td>
                                    <Td className="text-right tabular-nums">{encoding.databases || '—'}</Td>
                                </tr>
                            ))}
                        </Tbody>
                    </Table>
                </section>

                <section className="xl:col-span-2">
                    <h2 className="mb-2 font-semibold">Collations ({collations.total})</h2>
                    <div className="mb-3">
                        <SearchBox value={text} onChange={setText} label="Filtrar collations" />
                    </div>
                    <Table>
                        <Thead>
                            <Th>Nombre</Th>
                            <Th>Proveedor</Th>
                            <Th className="hidden sm:table-cell">Codificación</Th>
                            <Th className="hidden md:table-cell">Collate / locale</Th>
                        </Thead>
                        <Tbody>
                            {collations.items.map((collation) => (
                                <tr key={`${collation.schema}.${collation.name}.${collation.encoding}`}>
                                    <Td className="break-all">
                                        {collation.name}{' '}
                                        {!collation.deterministic && <Badge tone="amber">no determinista</Badge>}
                                    </Td>
                                    <Td>{collation.provider}</Td>
                                    <Td className="hidden sm:table-cell">{collation.encoding ?? 'cualquiera'}</Td>
                                    <Td className="hidden font-mono text-xs md:table-cell">
                                        {collation.locale ?? collation.collate ?? '—'}
                                    </Td>
                                </tr>
                            ))}
                            {collations.items.length === 0 && (
                                <EmptyRow columns={4}>Ninguna collation coincide.</EmptyRow>
                            )}
                        </Tbody>
                    </Table>
                    {pages > 1 && (
                        <Card className="mt-3 flex items-center justify-between !p-2 sm:!p-3">
                            <Button variant="secondary" disabled={page <= 1} onClick={() => go(page - 1)}>
                                Anterior
                            </Button>
                            <span className="text-sm text-gray-500 dark:text-gray-400">
                                Página {page} de {pages}
                            </span>
                            <Button variant="secondary" disabled={page >= pages} onClick={() => go(page + 1)}>
                                Siguiente
                            </Button>
                        </Card>
                    )}
                </section>
            </div>
        </>
    );
}
