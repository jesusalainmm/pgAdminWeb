import { Head, usePage } from '@inertiajs/react';
import SqlWorkspace from '../../components/sql/SqlWorkspace';
import { PageHeader } from '../../components/ui/PageHeader';
import type { Nav } from '../../types';

export default function Editor({ nav, initial }: { nav: Nav; initial: string | null }) {
    const place = usePage().url.split('?')[0] ?? '';
    const where = [nav.database, nav.schema, nav.object].filter(Boolean).join('.');

    return (
        <>
            <Head title={`SQL · ${where}`} />
            <PageHeader title="SQL" subtitle={<span className="font-mono">{where}</span>} />
            {/* Another database, schema or table is another editor, with a script and results of its own. */}
            <SqlWorkspace
                key={place}
                place={place}
                database={nav.database}
                schema={nav.schema}
                initial={initial ?? ''}
            />
        </>
    );
}
