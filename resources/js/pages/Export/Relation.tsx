import { Head } from '@inertiajs/react';
import ExportForm, { type DumpStatus } from '../../components/transfer/ExportForm';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { urls } from '../../lib/navigation';
import type { ExportFormat } from '../../lib/transfer';
import type { Nav, RelationInfo } from '../../types';

interface Props {
    nav: Nav;
    relation: RelationInfo;
    dump: DumpStatus;
}

export default function Relation({ nav, relation, dump }: Props) {
    const schema = nav.schema ?? '';
    const name = nav.object ?? '';
    // A sequence has no rows to speak of, and only a table's can be inserted back.
    const formats: ExportFormat[] =
        relation.kind === 'sequences'
            ? ['dump']
            : relation.kind === 'tables'
              ? ['csv', 'json', 'sql', 'dump']
              : ['csv', 'json', 'dump'];

    return (
        <>
            <Head title={`Exportar · ${name}`} />
            <PageHeader title={`Exportar ${name}`} subtitle={`${nav.database} · ${schema}`} />
            <Card className="max-w-3xl">
                <ExportForm
                    url={urls.relationExports(nav.database, schema, nav.kind ?? '', name)}
                    formats={formats}
                    dump={dump}
                />
            </Card>
        </>
    );
}
