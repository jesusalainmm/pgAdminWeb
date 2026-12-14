import { Head } from '@inertiajs/react';
import ExportForm, { type DumpStatus } from '../../components/transfer/ExportForm';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { urls } from '../../lib/navigation';
import type { Nav } from '../../types';

interface Props {
    nav: Nav;
    schemas: string[];
    dump: DumpStatus;
}

export default function Database({ nav, schemas, dump }: Props) {
    return (
        <>
            <Head title={`Exportar · ${nav.database}`} />
            <PageHeader
                title={`Exportar la base de datos ${nav.database}`}
                subtitle="Se hace con pg_dump, en una sola foto coherente de los datos."
            />
            <Card className="max-w-3xl">
                <ExportForm url={urls.databaseExports(nav.database)} formats={['dump']} dump={dump} schemas={schemas} />
            </Card>
        </>
    );
}
