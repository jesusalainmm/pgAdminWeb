import { faDatabase } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Head, Link } from '@inertiajs/react';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { urls } from '../../lib/navigation';

export default function Server({ databases }: { databases: string[] }) {
    return (
        <>
            <Head title="Importar" />
            <PageHeader title="Importar" subtitle="Elige la base de datos en la que se ejecutará el archivo SQL." />
            <Card className="max-w-3xl">
                <ul className="grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
                    {databases.map((database) => (
                        <li key={database}>
                            <Link
                                href={urls.databaseImport(database)}
                                className="flex min-h-10 items-center gap-2 rounded border border-gray-200 px-3 py-2 text-sm hover:border-blue-500 dark:border-gray-700"
                            >
                                <FontAwesomeIcon icon={faDatabase} className="text-gray-400" />
                                <span className="min-w-0 break-all">{database}</span>
                            </Link>
                        </li>
                    ))}
                </ul>
                <p className="mt-4 text-sm text-gray-500 dark:text-gray-400">
                    Para cargar un CSV, abre la tabla y usa su pestaña «Importar».
                </p>
            </Card>
        </>
    );
}
