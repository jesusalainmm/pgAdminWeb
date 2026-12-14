import { faDatabase, faDownload } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Head, Link } from '@inertiajs/react';
import { useState } from 'react';
import type { DumpStatus } from '../../components/transfer/ExportForm';
import { Button } from '../../components/ui/form';
import { FormError } from '../../components/ui/Modal';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { urls } from '../../lib/navigation';
import { download } from '../../lib/transfer';

export default function Server({ databases, dump }: { databases: string[]; dump: DumpStatus }) {
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');

    const globals = async () => {
        setBusy(true);
        setError('');

        try {
            await download(urls.serverExports(), { format: 'dump' });
        } catch (failure) {
            setError(failure instanceof Error ? failure.message : 'No se pudo exportar.');
        } finally {
            setBusy(false);
        }
    };

    return (
        <>
            <Head title="Exportar" />
            <PageHeader title="Exportar" subtitle="Cada base de datos se exporta por separado." />

            <div className="space-y-4">
                <Card className="max-w-3xl">
                    <h2 className="mb-3 text-base font-semibold">Bases de datos</h2>
                    <ul className="grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
                        {databases.map((database) => (
                            <li key={database}>
                                <Link
                                    href={urls.databaseExport(database)}
                                    className="flex min-h-10 items-center gap-2 rounded border border-gray-200 px-3 py-2 text-sm hover:border-blue-500 dark:border-gray-700"
                                >
                                    <FontAwesomeIcon icon={faDatabase} className="text-gray-400" />
                                    <span className="min-w-0 break-all">{database}</span>
                                </Link>
                            </li>
                        ))}
                    </ul>
                </Card>

                <Card className="max-w-3xl">
                    <h2 className="mb-1 text-base font-semibold">Roles y tablespaces</h2>
                    <p className="mb-3 text-sm text-gray-500 dark:text-gray-400">
                        No pertenecen a ninguna base de datos, así que no van en sus volcados. Se exportan sin las
                        contraseñas de los roles.
                    </p>
                    <div className="space-y-3">
                        <FormError message={error || (dump.error ?? undefined)} />
                        <Button onClick={() => void globals()} disabled={busy || dump.version === null}>
                            <FontAwesomeIcon icon={faDownload} />
                            {busy ? 'Preparando…' : 'Exportar roles y tablespaces'}
                        </Button>
                    </div>
                </Card>
            </div>
        </>
    );
}
