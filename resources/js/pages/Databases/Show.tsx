import { faFolder } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Head, Link } from '@inertiajs/react';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { urls } from '../../lib/navigation';
import type { Nav } from '../../types';

interface Props {
    nav: Nav;
    schemas: { name: string; system: boolean; tables: number }[];
}

export default function Show({ nav, schemas }: Props) {
    return (
        <>
            <Head title={nav.database} />
            <PageHeader
                title={`Base de datos ${nav.database}`}
                subtitle={`${schemas.length} ${schemas.length === 1 ? 'esquema' : 'esquemas'}`}
            />

            <Card className="max-w-4xl overflow-x-auto !p-0">
                <table className="w-full text-sm">
                    <thead className="border-b border-gray-200 text-left text-xs text-gray-500 uppercase dark:border-gray-700 dark:text-gray-400">
                        <tr>
                            <th scope="col" className="px-4 py-2 font-medium">
                                Esquema
                            </th>
                            <th scope="col" className="px-4 py-2 text-right font-medium">
                                Tablas
                            </th>
                        </tr>
                    </thead>
                    <tbody className="divide-y divide-gray-100 dark:divide-gray-700/60">
                        {schemas.map((schema) => (
                            <tr key={schema.name} className="hover:bg-gray-50 dark:hover:bg-gray-700/40">
                                <td className="px-4 py-2">
                                    <Link
                                        href={urls.schema(nav.database, schema.name)}
                                        className="inline-flex items-center gap-2 text-blue-700 hover:underline dark:text-blue-300"
                                    >
                                        <FontAwesomeIcon icon={faFolder} className="text-amber-500" />
                                        {schema.name}
                                    </Link>
                                    {schema.system && (
                                        <span className="ml-2 rounded bg-gray-200 px-1.5 py-0.5 text-xs text-gray-600 dark:bg-gray-700 dark:text-gray-300">
                                            sistema
                                        </span>
                                    )}
                                </td>
                                <td className="px-4 py-2 text-right tabular-nums">{schema.tables}</td>
                            </tr>
                        ))}
                        {schemas.length === 0 && (
                            <tr>
                                <td colSpan={2} className="px-4 py-6 text-center text-gray-500 dark:text-gray-400">
                                    Este usuario no puede ver ningún esquema de la base de datos.
                                </td>
                            </tr>
                        )}
                    </tbody>
                </table>
            </Card>
        </>
    );
}
