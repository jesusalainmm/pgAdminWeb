import { faPlus } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Head, Link } from '@inertiajs/react';
import { useState } from 'react';
import NewTypeDialog from '../../components/objects/NewTypeDialog';
import { Button, inputClass } from '../../components/ui/form';
import { PageHeader } from '../../components/ui/PageHeader';
import Pager from '../../components/ui/Pager';
import { Badge, EmptyRow, SearchBox, Table, Tbody, Td, Th, Thead } from '../../components/ui/Table';
import { urls } from '../../lib/navigation';
import { useListing } from '../../lib/useListing';
import type { Listing, ListingQuery, Nav, TypeKind, TypeSummary } from '../../types';

const KINDS: Record<TypeKind, string> = {
    enum: 'Enumerado',
    composite: 'Compuesto',
    domain: 'Dominio',
    range: 'Rango',
    multirange: 'Multirrango',
};

export default function Index({
    nav,
    types,
    query,
    schemas,
}: {
    nav: Nav;
    types: Listing<TypeSummary>;
    query: ListingQuery;
    schemas: string[];
}) {
    const database = nav.database;
    const { filter, search, visit } = useListing(urls.types(database), query);
    const [creating, setCreating] = useState(false);

    return (
        <>
            <Head title={`Tipos · ${database}`} />
            <PageHeader title="Tipos y dominios" subtitle={`Los tipos propios de ${database}`}>
                <Button onClick={() => setCreating(true)} disabled={schemas.length === 0}>
                    <FontAwesomeIcon icon={faPlus} />
                    Nuevo tipo
                </Button>
            </PageHeader>

            <div className="mb-3 flex flex-wrap items-center gap-x-4 gap-y-2">
                <select
                    aria-label="Esquema"
                    className={`${inputClass} sm:w-56`}
                    value={query.schema ?? ''}
                    onChange={(event) => visit({ schema: event.target.value || null })}
                >
                    <option value="">Todos los esquemas</option>
                    {schemas.map((schema) => (
                        <option key={schema}>{schema}</option>
                    ))}
                </select>
                <SearchBox value={filter} onChange={search} label="Filtrar por nombre" />
                <span className="text-sm text-gray-500 dark:text-gray-400">
                    {types.total === 1 ? '1 tipo' : `${types.total} tipos`}
                </span>
            </div>

            <Table>
                <Thead>
                    <Th>Nombre</Th>
                    <Th>Clase</Th>
                    <Th className="hidden md:table-cell">Propietario</Th>
                    <Th className="hidden lg:table-cell">Comentario</Th>
                </Thead>
                <Tbody>
                    {types.items.length === 0 && (
                        <EmptyRow columns={4}>
                            {query.filter || query.schema
                                ? 'Ningún tipo coincide con el filtro.'
                                : 'Esta base de datos no tiene tipos propios.'}
                        </EmptyRow>
                    )}
                    {types.items.map((type) => (
                        <tr key={type.oid} className="hover:bg-gray-50 dark:hover:bg-gray-700/40">
                            <Td>
                                <Link
                                    href={urls.type(database, type.oid)}
                                    className="break-all text-blue-700 hover:underline dark:text-blue-300"
                                >
                                    {type.schema}.{type.name}
                                </Link>
                                {type.extension && (
                                    <>
                                        {' '}
                                        <Badge>extensión {type.extension}</Badge>
                                    </>
                                )}
                            </Td>
                            <Td>{KINDS[type.kind]}</Td>
                            <Td className="hidden md:table-cell">{type.owner}</Td>
                            <Td className="hidden max-w-xs truncate text-gray-500 lg:table-cell dark:text-gray-400">
                                {type.comment}
                            </Td>
                        </tr>
                    ))}
                </Tbody>
            </Table>

            <Pager page={query.page} pageSize={query.pageSize} total={types.total} onPage={(page) => visit({ page })} />

            {creating && (
                <NewTypeDialog
                    database={database}
                    schemas={schemas}
                    initialSchema={query.schema}
                    onClose={() => setCreating(false)}
                />
            )}
        </>
    );
}
