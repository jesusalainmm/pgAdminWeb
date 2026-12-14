import { Head } from '@inertiajs/react';
import ExportForm, { type DumpStatus } from '../../components/transfer/ExportForm';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { urls } from '../../lib/navigation';
import type { Nav } from '../../types';

export default function Schema({ nav, dump }: { nav: Nav; dump: DumpStatus }) {
    const schema = nav.schema ?? '';

    return (
        <>
            <Head title={`Exportar · ${schema}`} />
            <PageHeader title={`Exportar el esquema ${schema}`} subtitle={`De la base de datos ${nav.database}.`} />
            <Card className="max-w-3xl">
                <ExportForm
                    url={urls.databaseExports(nav.database)}
                    formats={['dump']}
                    extra={{ schema }}
                    dump={dump}
                    note={
                        <p className="text-sm text-gray-500 dark:text-gray-400">
                            Solo se incluye lo que está en este esquema: lo que use de otros (tipos, funciones, tablas
                            referenciadas) debe existir donde lo restaures.
                        </p>
                    }
                />
            </Card>
        </>
    );
}
