import { faPlus } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Head, router } from '@inertiajs/react';
import { Link } from '@inertiajs/react';
import { Button, inputClass } from '../../components/ui/form';
import { PageHeader } from '../../components/ui/PageHeader';
import Pager from '../../components/ui/Pager';
import { Badge, EmptyRow, SearchBox, Table, Tbody, Td, Th, Thead } from '../../components/ui/Table';
import { urls } from '../../lib/navigation';
import { useListing } from '../../lib/useListing';
import type { Listing, ListingQuery, Nav, RoutineKind, RoutineSummary } from '../../types';

const KINDS: Record<RoutineKind, string> = {
    function: 'Función',
    procedure: 'Procedimiento',
    aggregate: 'Agregado',
    window: 'De ventana',
};

export default function Index({
    nav,
    routines,
    query,
    schemas,
}: {
    nav: Nav;
    routines: Listing<RoutineSummary>;
    query: ListingQuery;
    schemas: string[];
}) {
    const database = nav.database;
    const { filter, search, visit } = useListing(urls.routines(database), query);

    return (
        <>
            <Head title={`Rutinas · ${database}`} />
            <PageHeader title="Rutinas" subtitle={`Funciones y procedimientos de ${database}`}>
                <div className="flex flex-wrap gap-2">
                    <Button onClick={() => router.get(urls.newRoutine(database, 'function'))}>
                        <FontAwesomeIcon icon={faPlus} />
                        Nueva función
                    </Button>
                    <Button variant="secondary" onClick={() => router.get(urls.newRoutine(database, 'procedure'))}>
                        <FontAwesomeIcon icon={faPlus} />
                        Nuevo procedimiento
                    </Button>
                </div>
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
                    {routines.total === 1 ? '1 rutina' : `${routines.total} rutinas`}
                </span>
            </div>

            <Table>
                <Thead>
                    <Th>Nombre</Th>
                    <Th className="hidden sm:table-cell">Tipo</Th>
                    <Th>Devuelve</Th>
                    <Th className="hidden md:table-cell">Lenguaje</Th>
                    <Th className="hidden lg:table-cell">Propietario</Th>
                </Thead>
                <Tbody>
                    {routines.items.length === 0 && (
                        <EmptyRow columns={5}>
                            {query.filter || query.schema
                                ? 'Ninguna rutina coincide con el filtro.'
                                : 'Esta base de datos no tiene funciones ni procedimientos propios.'}
                        </EmptyRow>
                    )}
                    {routines.items.map((routine) => (
                        <tr key={routine.oid} className="hover:bg-gray-50 dark:hover:bg-gray-700/40">
                            <Td>
                                <Link
                                    href={urls.routine(database, routine.oid)}
                                    className="break-all text-blue-700 hover:underline dark:text-blue-300"
                                >
                                    {routine.schema}.{routine.name}
                                </Link>
                                <span className="ml-1 font-mono text-xs break-all text-gray-500 dark:text-gray-400">
                                    ({routine.arguments})
                                </span>
                                {routine.extension && (
                                    <>
                                        {' '}
                                        <Badge>extensión {routine.extension}</Badge>
                                    </>
                                )}
                            </Td>
                            <Td className="hidden sm:table-cell">{KINDS[routine.kind]}</Td>
                            <Td className="font-mono text-xs break-all">{routine.returns ?? '—'}</Td>
                            <Td className="hidden md:table-cell">{routine.language}</Td>
                            <Td className="hidden lg:table-cell">{routine.owner}</Td>
                        </tr>
                    ))}
                </Tbody>
            </Table>

            <Pager
                page={query.page}
                pageSize={query.pageSize}
                total={routines.total}
                onPage={(page) => visit({ page })}
            />
        </>
    );
}
